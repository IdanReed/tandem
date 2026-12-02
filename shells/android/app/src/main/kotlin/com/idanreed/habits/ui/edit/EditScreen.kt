package com.idanreed.habits.ui.edit

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.idanreed.habits.R
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.EditEvent
import com.idanreed.habits.shared.EditVm
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.PickerVm
import com.idanreed.habits.shared.TextFieldVm
import com.idanreed.habits.ui.common.Toolbar
import com.idanreed.habits.ui.common.truncated
import com.idanreed.habits.ui.theme.HabitsColors
import com.idanreed.habits.ui.theme.LocalHabitsColors
import com.idanreed.habits.ui.theme.Material
import com.idanreed.habits.ui.theme.wholePx

/**
 * Upstream `EditHabitActivity` (`activity_edit_habit.xml`): outlined form
 * boxes with floating labels; the toolbar takes the habit's colour in light
 * mode. Text stays local until Save sends every field (docs/core.md).
 */
@Composable
fun EditScreen(vm: EditVm, onEvent: (Event) -> Unit, modifier: Modifier = Modifier) {
    val colors = LocalHabitsColors.current
    // Local text, reset whenever the core opens a new form.
    var name by remember(vm.formId) { mutableStateOf(vm.name.text) }
    var question by remember(vm.formId) { mutableStateOf(vm.question.text) }
    var notes by remember(vm.formId) { mutableStateOf(vm.notes.text) }
    var category by remember(vm.formId) { mutableStateOf(vm.category.text) }
    var unit by remember(vm.formId) { mutableStateOf(vm.unit?.text ?: "") }
    var target by remember(vm.formId) { mutableStateOf(vm.target?.text ?: "") }
    val edit = { e: EditEvent -> onEvent(Event.Edit(e)) }

    Column(modifier.fillMaxSize().background(colors.contrast0)) {
        Toolbar(
            title = vm.title,
            background = colors.toolbar(vm.color),
            onBack = { onEvent(Event.App(AppEvent.Back)) },
            backTag = "edit-back",
        ) {
            // Upstream's white MDC OutlinedButton (`activity_edit_habit.xml:48-58`):
            // 48 dp tall and at least 88 dp wide, the 1 dp outline inset 6 dp
            // (truncated) top and bottom with 4 dp corners, 16 dp around the
            // text; the Button text appearance is 14 sp medium caps with
            // 0.0892857 em tracking (T5 D10).
            Box(
                Modifier.padding(end = 16.dp)
                    .height(48.dp)
                    .widthIn(min = 88.dp)
                    .clickable { edit(EditEvent.Save(name, question, notes, category, unit, target)) }
                    .padding(vertical = 6.dp.truncated)
                    .border(1.dp, Color.White, RoundedCornerShape(4.dp))
                    .padding(horizontal = 16.dp)
                    .testTag("save"),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    vm.saveLabel.uppercase(),
                    color = Color.White,
                    fontSize = 14.sp.wholePx,
                    fontWeight = FontWeight.Medium,
                    letterSpacing = 0.0892857.em,
                )
            }
        }
        Column(
            Modifier.weight(1f)
                .verticalScroll(rememberScrollState())
                .windowInsetsPadding(WindowInsets.navigationBars.union(WindowInsets.ime))
                .padding(top = 8.dp, start = 4.dp, end = 4.dp),
        ) {
            Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
                FormBox(vm.name.label, Modifier.weight(1f)) {
                    FormInput(vm.name, name, { name = it }, "name", maxLines = 2, maxLength = 50)
                }
                FormBox(vm.colorLabel, Modifier.width(80.dp).fillMaxHeight(), fill = true) {
                    // An AppCompatButton with 16/8 dp margins; its background is
                    // inset 4/6 dp (truncated) with 2 dp corners and a 2 dp
                    // elevation, tinted with the habit colour.
                    Box(
                        Modifier.fillMaxSize()
                            .padding(horizontal = 16.dp, vertical = 8.dp)
                            .clickable { edit(EditEvent.PickColor) }
                            .padding(horizontal = 4.dp.truncated, vertical = 6.dp.truncated)
                            .shadow(2.dp, RoundedCornerShape(2.dp))
                            .background(colors.palette(vm.color), RoundedCornerShape(2.dp))
                            .testTag("color-button"),
                    )
                }
            }
            FormBox(vm.question.label) { FormInput(vm.question, question, { question = it }, "question") }
            vm.frequency?.let { f ->
                FormBox(f.label) { Dropdown(f, "frequency") { edit(EditEvent.PickFrequency) } }
            }
            vm.unit?.let { u ->
                FormBox(u.label) { FormInput(u, unit, { unit = it }, "unit", maxLines = 1) }
            }
            vm.target?.let { t ->
                Row(Modifier.fillMaxWidth()) {
                    FormBox(t.label, Modifier.weight(1f)) {
                        FormInput(t, target, { target = it }, "target", maxLines = 1, keyboard = KeyboardType.Decimal)
                    }
                    vm.numericalFrequency?.let { f ->
                        FormBox(f.label, Modifier.weight(1f)) {
                            Dropdown(f, "numerical-frequency", valueColor = colors.contrast100) {
                                edit(EditEvent.PickFrequency)
                            }
                        }
                    }
                }
            }
            vm.targetType?.let { t ->
                FormBox(t.label) {
                    Dropdown(t, "target-type", valueColor = colors.contrast100) { edit(EditEvent.PickTargetType) }
                }
            }
            FormBox(vm.reminderTime.label) {
                Dropdown(vm.reminderTime, "reminder-time") { edit(EditEvent.PickReminderTime) }
                vm.reminderDays?.let { days ->
                    Box(Modifier.fillMaxWidth().height(1.dp).background(colors.contrast20))
                    Dropdown(days, "reminder-days") { edit(EditEvent.PickReminderDays) }
                }
            }
            FormBox(vm.notes.label) { FormInput(vm.notes, notes, { notes = it }, "notes") }
            FormBox(vm.category.label) {
                FormInput(vm.category, category, { category = it }, "category", maxLines = 1, hint = false)
            }
        }
    }
}

/**
 * `FormOuterBox` (4 dp around, 8 dp below) holding a `FormInnerBox`: a 1 dp
 * contrast20 outline with 4 dp corners and its drawable's 8 dp top padding,
 * laid out as a vertical LinearLayout of the `FormLabel` (margins −15 dp
 * above, −4 dp below, so it straddles the outline) and the field.
 *
 * LinearLayout never lets negative margins shrink its height
 * (`mTotalLength = max(total, total + child + margins)`), so the box is the
 * 8 dp padding plus the field, while the field starts at 8 dp − 15 dp +
 * label − 4 dp: at 420 dpi 14 px down, leaving 7 px under it (T5 D6). With
 * [fill] the field takes the box's height less that 8 dp, as a
 * `match_parent` child does.
 */
@Composable
private fun FormBox(
    label: String,
    modifier: Modifier = Modifier.fillMaxWidth(),
    fill: Boolean = false,
    content: @Composable () -> Unit,
) {
    val colors = LocalHabitsColors.current
    Layout(
        content = {
            Box(Modifier.border(1.dp, colors.contrast20, RoundedCornerShape(4.dp)))
            Text(
                label,
                color = colors.text,
                fontSize = 12.sp.wholePx,
                modifier = Modifier.padding(start = 8.dp).background(colors.contrast0).padding(horizontal = 8.dp),
            )
            Column { content() }
        },
        modifier = modifier.padding(start = 4.dp, end = 4.dp, top = 4.dp, bottom = 8.dp),
    ) { (outline, labelText, field), constraints ->
        // Resource dimensions: a drawable's padding and margins round to
        // whole pixels (a negative one away from zero).
        val padding = 8.dp.roundToPx()
        val marginTop = -(15.dp.toPx() + 0.5f).toInt()
        val marginBottom = -(4.dp.toPx() + 0.5f).toInt()
        val width = constraints.maxWidth
        val labelP = labelText.measure(Constraints(maxWidth = width))
        val fieldTop = padding + marginTop + labelP.height + marginBottom
        val used = maxOf(padding, fieldTop)
        val fieldP =
            if (fill && constraints.hasBoundedHeight) {
                val h = (constraints.maxHeight - used).coerceAtLeast(0)
                field.measure(Constraints.fixed(width, h))
            } else {
                field.measure(Constraints(minWidth = width, maxWidth = width))
            }
        val height = if (fill && constraints.hasBoundedHeight) constraints.maxHeight else used + fieldP.height
        val outlineP = outline.measure(Constraints.fixed(width, height))
        layout(width, height) {
            outlineP.place(0, 0)
            fieldP.place(0, fieldTop)
            labelP.place(0, padding + marginTop)
        }
    }
}

/**
 * `FormInput`: 16 dp padding, 16 sp; errors under it. The text and hint take
 * the theme's `textColorPrimary` and `textColorHint` (T5 D12).
 */
@Composable
private fun FormInput(
    vm: TextFieldVm,
    value: String,
    onChange: (String) -> Unit,
    tag: String,
    maxLines: Int = Int.MAX_VALUE,
    maxLength: Int = Int.MAX_VALUE,
    keyboard: KeyboardType = KeyboardType.Text,
    hint: Boolean = true,
) {
    val colors = LocalHabitsColors.current
    Column(Modifier.fillMaxWidth().padding(16.dp)) {
        Box {
            if (value.isEmpty() && hint && vm.hint.isNotEmpty()) Text(vm.hint, color = colors.editHint, fontSize = 16.sp.wholePx)
            BasicTextField(
                value = value,
                onValueChange = { if (it.length <= maxLength) onChange(it) },
                maxLines = maxLines,
                singleLine = maxLines == 1,
                // EditText metrics: line height with font padding.
                textStyle =
                    TextStyle(color = colors.editText, fontSize = 16.sp.wholePx, platformStyle = PlatformTextStyle(includeFontPadding = true)),
                cursorBrush = SolidColor(colors.accent),
                keyboardOptions =
                    KeyboardOptions(
                        capitalization = if (keyboard == KeyboardType.Text) KeyboardCapitalization.Sentences else KeyboardCapitalization.None,
                        keyboardType = keyboard,
                    ),
                modifier = Modifier.fillMaxWidth().testTag(tag),
            )
        }
        vm.error?.let { error ->
            Row(Modifier.padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(painterResource(R.drawable.ic_error), null, tint = Material.errorRed, modifier = Modifier.size(16.dp))
                Text(error, color = Material.errorRed, fontSize = 12.sp.wholePx, modifier = Modifier.padding(start = 4.dp).testTag("$tag-error"))
            }
        }
    }
}

/** MDC `textColorPrimary`: 87% black, or white in the dark themes. */
private val HabitsColors.editText: Color get() = if (dark) Color.White else Color(0xDE000000)

/** MDC `textColorHint`: 60% black, or 60% white in the dark themes. */
private val HabitsColors.editHint: Color get() = if (dark) Color(0x99FFFFFF) else Color(0x99000000)

/**
 * `FormDropdown`: a TextView with the drop-down arrow as its end drawable:
 * the text at the top of the content, the arrow centred on it.
 */
@Composable
private fun Dropdown(vm: PickerVm, tag: String, valueColor: Color? = null, onClick: () -> Unit) {
    val colors = LocalHabitsColors.current
    Row(
        Modifier.fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 14.dp)
            .testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(vm.value, color = valueColor ?: colors.text, fontSize = 16.sp.wholePx, modifier = Modifier.weight(1f).align(Alignment.Top))
        Icon(painterResource(R.drawable.ic_arrow_drop_down_dark), null, tint = colors.contrast60)
    }
}
