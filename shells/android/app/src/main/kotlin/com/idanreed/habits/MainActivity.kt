package com.idanreed.habits

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import com.idanreed.habits.core.Core
import com.idanreed.habits.shared.Event

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            MaterialTheme {
                Surface(modifier = Modifier.fillMaxSize()) { CounterScreen() }
            }
        }
    }
}

/** Renders the core's ViewModel; buttons only send events. */
@Composable
fun CounterScreen(core: Core = viewModel()) {
    Column(
        modifier = Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = core.view.count,
            style = MaterialTheme.typography.displayLarge,
            modifier = Modifier.testTag("count"),
        )
        Row(
            modifier = Modifier.padding(top = 24.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Button(
                onClick = { core.update(Event.DECREMENT) },
                modifier = Modifier.testTag("decrement"),
            ) { Text("−") }
            FilledTonalButton(
                onClick = { core.update(Event.RESET) },
                modifier = Modifier.testTag("reset"),
            ) { Text("Reset") }
            Button(
                onClick = { core.update(Event.INCREMENT) },
                modifier = Modifier.testTag("increment"),
            ) { Text("+") }
        }
    }
}
