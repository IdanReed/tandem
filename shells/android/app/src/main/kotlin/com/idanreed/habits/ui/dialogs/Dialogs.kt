package com.idanreed.habits.ui.dialogs

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TimeInput
import androidx.compose.material3.TimePicker
import androidx.compose.material3.TimePickerDefaults
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.DialogProperties
import com.idanreed.habits.R
import com.idanreed.habits.shared.ChoiceCardVm
import com.idanreed.habits.shared.DialogEvent
import com.idanreed.habits.shared.DialogVm
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.FrequencyChoice
import com.idanreed.habits.shared.FrequencyPickerVm
import com.idanreed.habits.shared.SnoozePickerViewModel
import com.idanreed.habits.ui.common.AlertFrame
import com.idanreed.habits.ui.common.DialogButton
import com.idanreed.habits.ui.common.FieldError
import com.idanreed.habits.ui.common.HabitsDialog
import com.idanreed.habits.ui.common.dialogSecondaryText
import com.idanreed.habits.ui.common.dialogText
import com.idanreed.habits.ui.theme.LocalHabitsColors
import com.idanreed.habits.ui.theme.Material
import com.idanreed.habits.ui.theme.wholePx

/** Every popup and picker the core can open (`ViewModel.dialog`). */
@Composable
fun DialogHost(dialog: DialogVm, onEvent: (Event) -> Unit) {
    val dismiss = { onEvent(Event.Dialog(DialogEvent.Dismissed(null))) }
    when (dialog) {
        is DialogVm.HabitType -> HabitTypeDialog(dialog, onEvent)
        is DialogVm.Checkmark -> CheckmarkPopup(dialog, onEvent)
        is DialogVm.Number -> NumberPopup(dialog, onEvent)
        is DialogVm.ColorPicker -> ColorPickerDialog(dialog, onEvent, dismiss)
        is DialogVm.TextInput -> TextInputDialog(dialog, onEvent, dismiss)
        is DialogVm.AuthServer -> AuthServerDialog(dialog, onEvent, dismiss)
        is DialogVm.Confirm -> ConfirmDialog(dialog, onEvent, dismiss)
        is DialogVm.Frequency -> FrequencyDialog(dialog.value, onEvent, dismiss)
        is DialogVm.Options -> OptionsDialog(dialog, onEvent, dismiss)
        is DialogVm.Time -> TimeDialog(dialog, onEvent, dismiss)
        is DialogVm.Weekdays -> WeekdaysDialog(dialog, onEvent, dismiss)
        is DialogVm.SnoozePicker -> SnoozeDialog(dialog.value, onEvent, dismiss)
    }
}

/** Upstream `HabitTypeDialog` (`select_habit_type.xml`): two cards over a dimmed screen. */
@Composable
fun HabitTypeDialog(d: DialogVm.HabitType, onEvent: (Event) -> Unit) {
    val dismiss = { onEvent(Event.Dialog(DialogEvent.Dismissed(null))) }
    HabitsDialog(
        onDismissRequest = dismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
        scrim = Color.Transparent,
    ) {
        Column(
            Modifier.fillMaxSize()
                .background(Color(0xA0000000))
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = dismiss),
            verticalArrangement = Arrangement.Center,
        ) {
            ChoiceCard(d.yesNo, "type-yes-no") { onEvent(Event.Dialog(DialogEvent.HabitTypePicked(false))) }
            ChoiceCard(d.measurable, "type-measurable") { onEvent(Event.Dialog(DialogEvent.HabitTypePicked(true))) }
        }
    }
}

/** `SelectHabitTypeButton`: card colour, 2 dp text-coloured border, 5 dp corners. */
@Composable
private fun ChoiceCard(card: ChoiceCardVm, tag: String, onClick: () -> Unit) {
    val colors = LocalHabitsColors.current
    val shape = RoundedCornerShape(5.dp)
    Column(
        Modifier.fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 8.dp)
            .shadow(6.dp, shape)
            .background(colors.cardBg, shape)
            .border(2.dp, colors.text, shape)
            .clickable(onClick = onClick)
            .padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 16.dp)
            .testTag(tag),
    ) {
        Text(card.title, color = colors.text, fontSize = 20.sp.wholePx, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(8.dp))
        Text(card.description, color = colors.text, fontSize = 14.sp.wholePx, lineHeight = 21.sp)
    }
}

/** com.android.colorpicker's dialog: 4 columns of small (48 dp) swatches; the current one is checked. */
@Composable
fun ColorPickerDialog(d: DialogVm.ColorPicker, onEvent: (Event) -> Unit, dismiss: () -> Unit) {
    val colors = LocalHabitsColors.current
    HabitsDialog(onDismissRequest = dismiss) {
        AlertFrame(d.title, buttons = emptyList()) {
            Column(
                Modifier.fillMaxWidth().padding(top = 16.dp, bottom = 24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                for (row in (0 until d.count).chunked(4)) {
                    Row {
                        for (i in row) {
                            Box(
                                Modifier.padding(4.dp)
                                    .size(48.dp)
                                    .background(colors.palette(i), CircleShape)
                                    .clickable { onEvent(Event.Dialog(DialogEvent.ColorPicked(i))) }
                                    .testTag("color:$i"),
                                contentAlignment = Alignment.Center,
                            ) {
                                if (i == d.selected) {
                                    Icon(painterResource(R.drawable.ic_done), null, tint = Color.White, modifier = Modifier.size(28.dp))
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * Upstream `CategoryDialog` and the server URL dialog; a refused value comes
 * back with its validation error under the field.
 */
@Composable
fun TextInputDialog(d: DialogVm.TextInput, onEvent: (Event) -> Unit, dismiss: () -> Unit) {
    val colors = LocalHabitsColors.current
    var text by remember(d) { mutableStateOf(d.text) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(d) { runCatching { focus.requestFocus() } }
    val confirm = { onEvent(Event.Dialog(DialogEvent.TextConfirmed(text))) }
    HabitsDialog(onDismissRequest = dismiss) {
        AlertFrame(
            d.title,
            buttons =
                listOf(
                    DialogButton(d.cancelLabel, "dialog-cancel", dismiss),
                    DialogButton(d.confirmLabel, "dialog-confirm", confirm),
                ),
        ) {
            Column(Modifier.padding(horizontal = 20.dp, vertical = 12.dp)) {
                TextField(
                    value = text,
                    onValueChange = { text = it },
                    singleLine = true,
                    isError = d.error != null,
                    placeholder = { Text(d.hint, color = colors.contrast60) },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { confirm() }),
                    colors =
                        TextFieldDefaults.colors(
                            focusedContainerColor = Color.Transparent,
                            unfocusedContainerColor = Color.Transparent,
                            errorContainerColor = Color.Transparent,
                            focusedIndicatorColor = colors.accent,
                            errorIndicatorColor = Material.errorRed,
                            cursorColor = colors.accent,
                            errorCursorColor = Material.errorRed,
                            focusedTextColor = colors.dialogText,
                            unfocusedTextColor = colors.dialogText,
                            errorTextColor = colors.dialogText,
                        ),
                    modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("text-input"),
                )
                d.error?.let { FieldError(it, "text-input-error") }
            }
        }
    }
}

/** Debug builds: the sign-in server (issuer URL and client id, beyond upstream). */
@Composable
fun AuthServerDialog(d: DialogVm.AuthServer, onEvent: (Event) -> Unit, dismiss: () -> Unit) {
    var issuer by remember(d) { mutableStateOf(d.issuer.text) }
    var clientId by remember(d) { mutableStateOf(d.clientId.text) }
    val confirm = { onEvent(Event.Dialog(DialogEvent.AuthServerSaved(issuer, clientId))) }
    HabitsDialog(onDismissRequest = dismiss) {
        AlertFrame(
            d.title,
            buttons =
                listOf(
                    DialogButton(d.cancelLabel, "dialog-cancel", dismiss),
                    DialogButton(d.confirmLabel, "dialog-confirm", confirm),
                ),
        ) {
            Column(Modifier.padding(horizontal = 20.dp, vertical = 12.dp)) {
                LabelledField(d.issuer.label, d.issuer.hint, issuer, { issuer = it }, KeyboardType.Uri, "auth-issuer")
                LabelledField(d.clientId.label, d.clientId.hint, clientId, { clientId = it }, KeyboardType.Ascii, "auth-client-id")
            }
        }
    }
}

@Composable
private fun LabelledField(
    label: String,
    hint: String,
    value: String,
    onChange: (String) -> Unit,
    keyboard: KeyboardType,
    tag: String,
) {
    val colors = LocalHabitsColors.current
    TextField(
        value = value,
        onValueChange = onChange,
        singleLine = true,
        label = { Text(label) },
        placeholder = { Text(hint, color = colors.contrast60) },
        keyboardOptions = KeyboardOptions(keyboardType = keyboard, imeAction = ImeAction.Next),
        colors =
            TextFieldDefaults.colors(
                focusedContainerColor = Color.Transparent,
                unfocusedContainerColor = Color.Transparent,
                focusedIndicatorColor = colors.accent,
                focusedLabelColor = colors.accent,
                cursorColor = colors.accent,
                focusedTextColor = colors.dialogText,
                unfocusedTextColor = colors.dialogText,
            ),
        modifier = Modifier.fillMaxWidth().testTag(tag),
    )
}

/** Upstream `ConfirmDeleteDialog` and other yes/no questions. */
@Composable
fun ConfirmDialog(d: DialogVm.Confirm, onEvent: (Event) -> Unit, dismiss: () -> Unit) {
    val colors = LocalHabitsColors.current
    HabitsDialog(onDismissRequest = dismiss) {
        AlertFrame(
            d.title,
            buttons =
                listOf(
                    DialogButton(d.cancelLabel, "dialog-cancel", dismiss),
                    DialogButton(d.confirmLabel, "dialog-confirm") { onEvent(Event.Dialog(DialogEvent.Confirmed)) },
                ),
        ) {
            Text(
                d.message,
                color = colors.dialogSecondaryText,
                fontSize = 16.sp.wholePx,
                modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 8.dp, bottom = 8.dp),
            )
        }
    }
}

/** Upstream `FrequencyPickerDialog`: one radio per form, with its number fields. */
@Composable
fun FrequencyDialog(vm: FrequencyPickerVm, onEvent: (Event) -> Unit, dismiss: () -> Unit) {
    var choice by remember(vm) { mutableStateOf(vm.selected) }
    // Upstream's fields come prefilled with examples ("3", "10", "14") when empty.
    var everyXDays by remember(vm) { mutableStateOf(vm.everyXDays.ifEmpty { "3" }) }
    var perWeek by remember(vm) { mutableStateOf(vm.xTimesPerWeek.ifEmpty { "3" }) }
    var perMonth by remember(vm) { mutableStateOf(vm.xTimesPerMonth.ifEmpty { "10" }) }
    var xTimes by remember(vm) { mutableStateOf(vm.xTimes.ifEmpty { "3" }) }
    var yDays by remember(vm) { mutableStateOf(vm.yDays.ifEmpty { "14" }) }
    HabitsDialog(onDismissRequest = dismiss) {
        AlertFrame(
            null,
            buttons =
                listOf(
                    DialogButton(vm.saveLabel, "dialog-confirm") {
                        onEvent(Event.Dialog(DialogEvent.FrequencySaved(choice, everyXDays, perWeek, perMonth, xTimes, yDays)))
                    },
                ),
        ) {
            Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp)) {
                FrequencyRow(FrequencyChoice.EVERYDAY, choice, { choice = it }, listOf(vm.everyDayLabel))
                FrequencyRow(
                    FrequencyChoice.EVERYXDAYS, choice, { choice = it }, vm.everyXDaysLabel,
                    listOf(Field(everyXDays, 3) { everyXDays = it }),
                )
                FrequencyRow(
                    FrequencyChoice.XTIMESPERWEEK, choice, { choice = it }, vm.xTimesPerWeekLabel,
                    listOf(Field(perWeek, 1) { perWeek = it }),
                )
                FrequencyRow(
                    FrequencyChoice.XTIMESPERMONTH, choice, { choice = it }, vm.xTimesPerMonthLabel,
                    listOf(Field(perMonth, 2) { perMonth = it }),
                )
                FrequencyRow(
                    FrequencyChoice.XTIMESPERYDAYS, choice, { choice = it }, vm.xTimesPerYDaysLabel,
                    listOf(Field(xTimes, 3) { xTimes = it }, Field(yDays, 3) { yDays = it }),
                )
            }
        }
    }
}

private class Field(val text: String, val maxLength: Int, val onChange: (String) -> Unit)

/** A radio, then the label parts with a number field between each (`addBeforeAfterText`). */
@Composable
private fun FrequencyRow(
    value: FrequencyChoice,
    selected: FrequencyChoice,
    onSelect: (FrequencyChoice) -> Unit,
    labels: List<String>,
    fields: List<Field> = emptyList(),
) {
    val colors = LocalHabitsColors.current
    Row(
        Modifier.fillMaxWidth().height(48.dp).testTag("freq:${value.name.lowercase()}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(
            selected = value == selected,
            onClick = { onSelect(value) },
            colors = RadioButtonDefaults.colors(selectedColor = colors.accent),
        )
        labels.forEachIndexed { i, label ->
            if (label.isNotEmpty()) Text(label, color = colors.dialogText, fontSize = 14.sp.wholePx)
            fields.getOrNull(i)?.let { f ->
                val shape = RoundedCornerShape(4.dp)
                BasicTextField(
                    value = f.text,
                    onValueChange = { if (it.length <= f.maxLength && it.all(Char::isDigit)) f.onChange(it) },
                    singleLine = true,
                    textStyle = TextStyle(color = colors.dialogText, fontSize = 14.sp.wholePx, textAlign = TextAlign.Center),
                    cursorBrush = SolidColor(colors.accent),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    modifier =
                        Modifier.padding(horizontal = 8.dp)
                            .width(50.dp)
                            .height(40.dp)
                            .background(colors.contrast0, shape)
                            .border(1.dp, colors.contrast20, shape)
                            .padding(8.dp)
                            .testTag("freq-field:${value.name.lowercase()}:$i"),
                    decorationBox = { inner -> Box(contentAlignment = Alignment.Center) { inner() } },
                )
            }
        }
    }
}

/** A single-choice list: target type, measurable frequency, theme, opacity, first weekday. */
@Composable
fun OptionsDialog(d: DialogVm.Options, onEvent: (Event) -> Unit, dismiss: () -> Unit) {
    val colors = LocalHabitsColors.current
    HabitsDialog(onDismissRequest = dismiss) {
        AlertFrame(d.title, buttons = emptyList()) {
            Column(Modifier.padding(top = 8.dp, bottom = 8.dp)) {
                d.options.forEachIndexed { i, option ->
                    Row(
                        Modifier.fillMaxWidth()
                            .height(48.dp)
                            .clickable { onEvent(Event.Dialog(DialogEvent.OptionPicked(i.toUInt()))) }
                            .padding(horizontal = 12.dp)
                            .testTag("option:$i"),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (d.selected != null) {
                            RadioButton(
                                selected = d.selected == i.toUInt(),
                                onClick = { onEvent(Event.Dialog(DialogEvent.OptionPicked(i.toUInt()))) },
                                colors = RadioButtonDefaults.colors(selectedColor = colors.accent),
                            )
                        } else {
                            Spacer(Modifier.width(12.dp))
                        }
                        Text(option, color = colors.dialogText, fontSize = 16.sp.wholePx)
                    }
                }
            }
        }
    }
}

/** Upstream's reminder `TimePickerDialog` (a dial, with Clear and Done). */
@Composable
fun TimeDialog(d: DialogVm.Time, onEvent: (Event) -> Unit, dismiss: () -> Unit) {
    val colors = LocalHabitsColors.current
    val state = rememberTimePickerState(initialHour = d.hour, initialMinute = d.minute, is24Hour = d.is24Hour)
    var keyboard by remember { mutableStateOf(false) }
    HabitsDialog(onDismissRequest = dismiss) {
        Surface(shape = RoundedCornerShape(2.dp), color = if (colors.dark) colors.contrast20 else Color.White, shadowElevation = 24.dp) {
            Column(Modifier.padding(top = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                val pickerColors =
                    TimePickerDefaults.colors(
                        selectorColor = colors.accent,
                        timeSelectorSelectedContainerColor = colors.accent.copy(alpha = 0.2f),
                        timeSelectorSelectedContentColor = colors.accent,
                        periodSelectorSelectedContainerColor = colors.accent.copy(alpha = 0.2f),
                        periodSelectorSelectedContentColor = colors.accent,
                    )
                if (keyboard) {
                    TimeInput(state, modifier = Modifier.padding(horizontal = 24.dp))
                } else {
                    TimePicker(state, colors = pickerColors, modifier = Modifier.padding(horizontal = 24.dp).testTag("time-picker"))
                }
                Row(Modifier.fillMaxWidth().padding(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        if (keyboard) "⏲" else "⌨",
                        color = colors.contrast60,
                        fontSize = 20.sp.wholePx,
                        modifier = Modifier.clickable { keyboard = !keyboard }.padding(12.dp).testTag("time-mode"),
                    )
                    Spacer(Modifier.weight(1f))
                    for ((label, tag, action) in
                        listOf(
                            Triple(d.clearLabel, "time-clear") { onEvent(Event.Dialog(DialogEvent.TimeCleared)) },
                            Triple(d.doneLabel, "time-done") { onEvent(Event.Dialog(DialogEvent.TimeSet(state.hour, state.minute))) },
                        )) {
                        Text(
                            label.uppercase(),
                            color = colors.accent,
                            fontSize = 14.sp.wholePx,
                            fontWeight = FontWeight.Medium,
                            modifier = Modifier.clickable(onClick = action).padding(12.dp).testTag(tag),
                        )
                    }
                }
            }
        }
    }
}

/** Upstream `WeekdayPickerDialog`: a multi-choice list, Saturday first. */
@Composable
fun WeekdaysDialog(d: DialogVm.Weekdays, onEvent: (Event) -> Unit, dismiss: () -> Unit) {
    val colors = LocalHabitsColors.current
    val selected = remember(d) { mutableStateListOf(*d.selected.toTypedArray()) }
    HabitsDialog(onDismissRequest = dismiss) {
        AlertFrame(
            d.title,
            buttons =
                listOf(
                    DialogButton(d.cancelLabel, "dialog-cancel", dismiss),
                    DialogButton(d.confirmLabel, "dialog-confirm") {
                        onEvent(Event.Dialog(DialogEvent.WeekdaysPicked(selected.toList())))
                    },
                ),
        ) {
            Column(Modifier.padding(top = 8.dp)) {
                d.names.forEachIndexed { i, name ->
                    Row(
                        Modifier.fillMaxWidth()
                            .height(48.dp)
                            .clickable { selected[i] = !selected[i] }
                            .padding(horizontal = 12.dp)
                            .testTag("weekday:$i"),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Checkbox(
                            checked = selected.getOrElse(i) { false },
                            onCheckedChange = { selected[i] = it },
                            colors = CheckboxDefaults.colors(checkedColor = colors.accent),
                        )
                        Text(name, color = colors.dialogText, fontSize = 16.sp.wholePx)
                    }
                }
            }
        }
    }
}

/** Upstream `SnoozeDelayPickerActivity`: the habit's name and the delays. */
@Composable
fun SnoozeDialog(vm: SnoozePickerViewModel, onEvent: (Event) -> Unit, dismiss: () -> Unit) {
    val colors = LocalHabitsColors.current
    HabitsDialog(onDismissRequest = dismiss) {
        AlertFrame(vm.title, buttons = emptyList()) {
            Column(Modifier.padding(top = 8.dp, bottom = 8.dp)) {
                vm.options.forEachIndexed { i, option ->
                    Text(
                        option.label,
                        color = colors.dialogText,
                        fontSize = 16.sp.wholePx,
                        modifier =
                            Modifier.fillMaxWidth()
                                .clickable { onEvent(Event.Dialog(DialogEvent.SnoozePicked(option.minutes))) }
                                .padding(horizontal = 24.dp, vertical = 14.dp)
                                .testTag("snooze:$i"),
                    )
                }
            }
        }
    }
}
