package com.idanreed.habits

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import com.idanreed.habits.core.Core
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.DialogEvent
import com.idanreed.habits.shared.DialogVm
import com.idanreed.habits.shared.EditEvent
import com.idanreed.habits.shared.EditVm
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.IntroEvent
import com.idanreed.habits.shared.ListEvent
import com.idanreed.habits.shared.ListRowVm
import com.idanreed.habits.shared.ListVm
import com.idanreed.habits.shared.RouteVm

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            MaterialTheme {
                Surface(modifier = Modifier.fillMaxSize()) { App() }
            }
        }
    }
}

/**
 * M2 skeleton UI: just enough of the core's ViewModel to create a habit and
 * see it listed (the M3 shell renders every screen). Widgets only send
 * events; text stays local until it is submitted.
 */
@Composable
fun App(core: Core = viewModel()) {
    val vm = core.view
    BackHandler(enabled = !vm.backExitsApp) { core.update(Event.App(AppEvent.Back)) }
    Column(
        modifier = Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (vm.loading) {
            Text("…", modifier = Modifier.testTag("loading"))
            return@Column
        }
        when (vm.stack.last()) {
            RouteVm.INTRO ->
                Button(
                    onClick = { core.update(Event.Intro(IntroEvent.DONE)) },
                    modifier = Modifier.testTag("intro-done"),
                ) { Text(vm.intro?.doneLabel ?: "") }
            RouteVm.EDIT -> vm.edit?.let { EditScreen(core, it) }
            else -> ListScreen(core, vm.list)
        }
    }
    when (val dialog = vm.dialog) {
        is DialogVm.HabitType -> HabitTypeDialog(core, dialog)
        else -> Unit
    }
}

@Composable
private fun ListScreen(core: Core, list: ListVm) {
    Text(list.title, style = MaterialTheme.typography.headlineMedium)
    for (row in list.rows) {
        when (row) {
            is ListRowVm.Habit ->
                Text(row.value.name, modifier = Modifier.testTag("habit:${row.value.name}"))
            is ListRowVm.Category -> Text(row.name, style = MaterialTheme.typography.labelLarge)
        }
    }
    list.empty?.let { Text(it.text, modifier = Modifier.testTag("empty")) }
    Button(
        onClick = { core.update(Event.List(ListEvent.CreateHabit)) },
        modifier = Modifier.testTag("add"),
    ) { Text(list.addLabel) }
}

@Composable
private fun HabitTypeDialog(core: Core, dialog: DialogVm.HabitType) {
    AlertDialog(
        onDismissRequest = { core.update(Event.Dialog(DialogEvent.Dismissed(null))) },
        confirmButton = {
            TextButton(
                onClick = { core.update(Event.Dialog(DialogEvent.HabitTypePicked(false))) },
                modifier = Modifier.testTag("type-yes-no"),
            ) { Text(dialog.yesNo.title) }
        },
        dismissButton = {
            TextButton(
                onClick = { core.update(Event.Dialog(DialogEvent.HabitTypePicked(true))) },
                modifier = Modifier.testTag("type-measurable"),
            ) { Text(dialog.measurable.title) }
        },
    )
}

@Composable
private fun EditScreen(core: Core, edit: EditVm) {
    var name by remember(edit.formId) { mutableStateOf(edit.name.text) }
    Text(edit.title, style = MaterialTheme.typography.headlineMedium)
    OutlinedTextField(
        value = name,
        onValueChange = { name = it },
        label = { Text(edit.name.label) },
        isError = edit.name.error != null,
        supportingText = { edit.name.error?.let { Text(it) } },
        modifier = Modifier.testTag("name"),
    )
    Button(
        onClick = {
            core.update(
                Event.Edit(
                    EditEvent.Save(
                        name = name,
                        question = edit.question.text,
                        notes = edit.notes.text,
                        category = edit.category.text,
                        unit = edit.unit?.text ?: "",
                        target = edit.target?.text ?: "",
                    ),
                ),
            )
        },
        modifier = Modifier.testTag("save"),
    ) { Text(edit.saveLabel) }
}
