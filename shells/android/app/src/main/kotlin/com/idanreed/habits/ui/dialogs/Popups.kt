package com.idanreed.habits.ui.dialogs

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.idanreed.habits.R
import com.idanreed.habits.shared.CheckmarkChoice
import com.idanreed.habits.shared.DialogEvent
import com.idanreed.habits.shared.DialogVm
import com.idanreed.habits.shared.Event
import com.idanreed.habits.ui.common.HabitsDialog
import com.idanreed.habits.ui.theme.Fa
import com.idanreed.habits.ui.theme.Fonts
import com.idanreed.habits.ui.theme.LocalHabitsColors

/**
 * Upstream `checkmark_popup.xml`: a 208×128 dp box (contrast0, 2 dp
 * contrast40 border, 5 dp corners) with the notes on top and a 48 dp row of
 * buttons, divided by 1 dp contrast40 lines.
 */
@Composable
private fun PopupFrame(content: @Composable () -> Unit) {
    val colors = LocalHabitsColors.current
    val shape = RoundedCornerShape(5.dp)
    Column(
        Modifier.widthIn(min = 208.dp, max = 320.dp)
            .heightIn(min = 128.dp)
            .background(colors.contrast0, shape)
            .border(2.dp, colors.contrast40, shape)
            .padding(2.dp),
    ) {
        content()
    }
}

@Composable
private fun Divider(vertical: Boolean) {
    val colors = LocalHabitsColors.current
    Box(
        (if (vertical) Modifier.width(1.dp).fillMaxHeight() else Modifier.height(1.dp).fillMaxWidth())
            .background(colors.contrast40),
    )
}

@Composable
private fun NotesField(notes: String, hint: String, onChange: (String) -> Unit, onDone: () -> Unit, modifier: Modifier) {
    val colors = LocalHabitsColors.current
    Box(modifier.fillMaxWidth().padding(4.dp), contentAlignment = Alignment.Center) {
        if (notes.isEmpty()) Text(hint, color = colors.contrast60, fontSize = 14.sp, textAlign = TextAlign.Center)
        BasicTextField(
            value = notes,
            onValueChange = onChange,
            textStyle = TextStyle(color = colors.text, fontSize = 14.sp, textAlign = TextAlign.Center),
            cursorBrush = SolidColor(colors.accent),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { onDone() }),
            modifier = Modifier.fillMaxWidth().testTag("popup-notes"),
        )
    }
}

/** `CheckmarkPopupBtn` (FontAwesome) or `NumericalPopupBtn` (bold caps). */
@Composable
private fun RowScope.PopupButton(
    label: String,
    color: Color,
    tag: String,
    fontAwesome: Boolean,
    weight: Boolean,
    onClick: () -> Unit,
) {
    Box(
        (if (weight) Modifier.weight(1f) else Modifier)
            .fillMaxHeight()
            .clickable(onClick = onClick)
            .padding(horizontal = if (weight) 0.dp else 12.dp)
            .testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            if (fontAwesome) label else label.uppercase(),
            color = color,
            fontSize = 12.sp,
            fontFamily = if (fontAwesome) Fonts.fontAwesome else null,
            fontWeight = if (fontAwesome) null else FontWeight.Bold,
        )
    }
}

/** Upstream `CheckmarkDialog`. Dismissing it keeps edited notes (`Dismissed { notes }`). */
@Composable
fun CheckmarkPopup(d: DialogVm.Checkmark, onEvent: (Event) -> Unit) {
    val colors = LocalHabitsColors.current
    var notes by remember(d) { mutableStateOf(d.notes) }
    val pick = { choice: CheckmarkChoice -> onEvent(Event.Dialog(DialogEvent.CheckmarkPicked(choice, notes))) }
    HabitsDialog(onDismissRequest = { onEvent(Event.Dialog(DialogEvent.Dismissed(notes))) }) {
        PopupFrame {
            NotesField(notes, d.notesHint, { notes = it }, { pick(CheckmarkChoice.KEEPVALUE) }, Modifier.heightIn(min = 76.dp))
            Divider(vertical = false)
            Row(Modifier.fillMaxWidth().height(48.dp)) {
                val habit = colors.palette(d.color)
                PopupButton(Fa.CHECK, habit, "popup-yes", fontAwesome = true, weight = true) { pick(CheckmarkChoice.YES) }
                if (d.showSkip) {
                    Divider(vertical = true)
                    PopupButton(Fa.SKIPPED, habit, "popup-skip", fontAwesome = true, weight = true) { pick(CheckmarkChoice.SKIP) }
                }
                Divider(vertical = true)
                PopupButton(Fa.TIMES, colors.contrast60, "popup-no", fontAwesome = true, weight = true) { pick(CheckmarkChoice.NO) }
                if (d.showUnknown) {
                    Divider(vertical = true)
                    PopupButton(Fa.QUESTION, colors.contrast60, "popup-unknown", fontAwesome = true, weight = true) {
                        pick(CheckmarkChoice.UNKNOWN)
                    }
                }
            }
        }
    }
}

/** Upstream `NumberDialog`: the value (focused, selected) and Save / Skip / "?". */
@Composable
fun NumberPopup(d: DialogVm.Number, onEvent: (Event) -> Unit) {
    val colors = LocalHabitsColors.current
    var notes by remember(d) { mutableStateOf(d.notes) }
    var value by remember(d) { mutableStateOf(TextFieldValue(d.value, TextRange(0, d.value.length))) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(d) { runCatching { focus.requestFocus() } }
    val save = { onEvent(Event.Dialog(DialogEvent.NumberSaved(value.text, notes))) }
    HabitsDialog(onDismissRequest = { onEvent(Event.Dialog(DialogEvent.Dismissed(notes))) }) {
        PopupFrame {
            NotesField(notes, d.notesHint, { notes = it }, save, Modifier.heightIn(min = 76.dp))
            Divider(vertical = false)
            Row(Modifier.fillMaxWidth().height(48.dp)) {
                BasicTextField(
                    value = value,
                    onValueChange = { value = it },
                    singleLine = true,
                    textStyle = TextStyle(color = colors.text, fontSize = 14.sp, textAlign = TextAlign.Center),
                    cursorBrush = SolidColor(colors.accent),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { save() }),
                    modifier =
                        Modifier.weight(2f)
                            .align(Alignment.CenterVertically)
                            .focusRequester(focus)
                            .testTag("number-value"),
                )
                Divider(vertical = true)
                PopupButton(d.saveLabel, colors.text, "number-save", fontAwesome = false, weight = false) { save() }
                if (d.showSkip) {
                    Divider(vertical = true)
                    PopupButton(stringResource(R.string.skip_day), colors.text, "number-skip", fontAwesome = false, weight = false) {
                        onEvent(Event.Dialog(DialogEvent.NumberSkipped(notes)))
                    }
                }
                if (d.showUnknown) {
                    Divider(vertical = true)
                    PopupButton(Fa.QUESTION, colors.contrast60, "number-unknown", fontAwesome = true, weight = true) {
                        onEvent(Event.Dialog(DialogEvent.NumberUnknown(notes)))
                    }
                }
            }
        }
    }
}
