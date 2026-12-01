package com.idanreed.habits.widgets

import android.appwidget.AppWidgetManager
import android.content.Context
import android.graphics.Bitmap
import android.widget.RemoteViews
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.widget.RemoteViewsCompat
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.action.Action
import androidx.glance.action.clickable
import androidx.glance.appwidget.AndroidRemoteViews
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.action.actionSendBroadcast
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.provideContent
import androidx.glance.background
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.ContentScale
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.padding
import androidx.glance.text.Text
import androidx.glance.text.TextAlign
import androidx.glance.text.TextStyle
import androidx.glance.unit.ColorProvider
import com.idanreed.habits.shared.HabitWidgetViewModel
import com.idanreed.habits.shared.StackWidgetViewModel
import com.idanreed.habits.shared.WidgetEvent
import com.idanreed.habits.shared.WidgetKind
import com.idanreed.habits.shared.WidgetTap
import com.idanreed.habits.shared.WidgetViewModel
import kotlin.math.max
import kotlin.math.roundToInt
import kotlin.math.sqrt

/**
 * One of the six widget types. What it shows comes from [WidgetDataStore]
 * (the core's `WidgetViewModel` for the widget id); it recomposes on every
 * put. Single habits draw as one bitmap (like upstream's `BaseWidget`),
 * stacks as a `StackView` of such bitmaps (`StackWidget`), the error as text.
 */
abstract class HabitGlanceWidget(val kind: WidgetKind) : GlanceAppWidget() {
    // Upstream draws each widget at its exact size (portrait and landscape).
    override val sizeMode: SizeMode = SizeMode.Exact

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val widgetId = GlanceAppWidgetManager(context).getAppWidgetId(id)
        val data = WidgetDataStore.flow(context, widgetId)
        provideContent {
            val view by data.collectAsState()
            WidgetBody(widgetId, view)
        }
    }

    companion object {
        private val widgets = WidgetKind.entries.associateWith { create(it) }

        fun of(kind: WidgetKind): HabitGlanceWidget = widgets.getValue(kind)

        private fun create(kind: WidgetKind): HabitGlanceWidget =
            when (kind) {
                WidgetKind.CHECKMARK -> CheckmarkWidget()
                WidgetKind.FREQUENCY -> FrequencyWidget()
                WidgetKind.SCORE -> ScoreWidget()
                WidgetKind.HISTORY -> HistoryWidget()
                WidgetKind.STREAKS -> StreakWidget()
                WidgetKind.TARGET -> TargetWidget()
            }
    }
}

class CheckmarkWidget : HabitGlanceWidget(WidgetKind.CHECKMARK)

class FrequencyWidget : HabitGlanceWidget(WidgetKind.FREQUENCY)

class ScoreWidget : HabitGlanceWidget(WidgetKind.SCORE)

class HistoryWidget : HabitGlanceWidget(WidgetKind.HISTORY)

class StreakWidget : HabitGlanceWidget(WidgetKind.STREAKS)

class TargetWidget : HabitGlanceWidget(WidgetKind.TARGET)

/**
 * The provider of one widget type. Placing a widget asks for a refresh (the
 * core then sends every widget's data); deleting one forgets it.
 */
abstract class HabitWidgetReceiver(kind: WidgetKind) : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = HabitGlanceWidget.of(kind)

    override fun onUpdate(context: Context, appWidgetManager: AppWidgetManager, appWidgetIds: IntArray) {
        super.onUpdate(context, appWidgetManager, appWidgetIds)
        // Periodic (updatePeriodMillis), after a reboot or an app update.
        HabitWidgets.send(WidgetEvent.Refresh)
    }

    override fun onDeleted(context: Context, appWidgetIds: IntArray) {
        super.onDeleted(context, appWidgetIds)
        for (id in appWidgetIds) {
            HabitWidgets.send(WidgetEvent.Removed(id))
            WidgetDataStore.remove(context, id)
        }
    }
}

class CheckmarkWidgetReceiver : HabitWidgetReceiver(WidgetKind.CHECKMARK)

class FrequencyWidgetReceiver : HabitWidgetReceiver(WidgetKind.FREQUENCY)

class ScoreWidgetReceiver : HabitWidgetReceiver(WidgetKind.SCORE)

class HistoryWidgetReceiver : HabitWidgetReceiver(WidgetKind.HISTORY)

class StreakWidgetReceiver : HabitWidgetReceiver(WidgetKind.STREAKS)

class TargetWidgetReceiver : HabitWidgetReceiver(WidgetKind.TARGET)

/** The widget's content for a stored view (none yet: empty, as upstream's blank `widget_wrapper`). */
@Composable
fun WidgetBody(widgetId: Int, view: WidgetViewModel?) {
    when (view) {
        null -> Box(GlanceModifier.fillMaxSize()) {}
        is WidgetViewModel.Single -> SingleWidget(widgetId, view.value)
        is WidgetViewModel.Stack -> StackedWidget(widgetId, view.value)
        is WidgetViewModel.Error -> ErrorWidget(view.label)
    }
}

/** The widget size in px. */
@Composable
private fun sizePx(): Pair<Int, Int> {
    val context = LocalContext.current
    val size = LocalSize.current
    val density = context.resources.displayMetrics.density
    return (size.width.value * density).roundToInt() to (size.height.value * density).roundToInt()
}

@Composable
private fun SingleWidget(widgetId: Int, vm: HabitWidgetViewModel) {
    val context = LocalContext.current
    val (w, h) = sizePx()
    val bitmap = remember(vm, w, h) { WidgetRenderer.render(context, vm, w, h) }
    Image(
        provider = ImageProvider(bitmap),
        contentDescription = vm.title,
        modifier = GlanceModifier.fillMaxSize().clickable(tapAction(context, widgetId, vm)),
        contentScale = ContentScale.Fit,
    )
}

/** What a tap does (`WidgetTap`): toggles go to a receiver, the rest open the app. */
internal fun tapAction(context: Context, widgetId: Int, vm: HabitWidgetViewModel): Action =
    when (vm.tap) {
        WidgetTap.TOGGLETODAY ->
            actionSendBroadcast(
                WidgetIntents.broadcast(context, widgetId, "toggle", WidgetEvent.ToggleRepetition(vm.uuid, vm.day)),
            )
        WidgetTap.EDITTODAY ->
            actionStartActivity(
                WidgetIntents.activity(context, widgetId, "edit", WidgetEvent.EditToday(vm.uuid, vm.day)),
            )
        WidgetTap.OPENHABIT ->
            actionStartActivity(WidgetIntents.activity(context, widgetId, "open", WidgetEvent.OpenHabit(vm.uuid)))
    }

/** `widget_error.xml`: white text on a 25% black, 4dp-rounded box. */
@Composable
private fun ErrorWidget(label: String) {
    Box(
        GlanceModifier
            .fillMaxSize()
            .background(ImageProvider(R.drawable.widgets_error_background))
            .padding(start = 8.dp, top = 4.dp, end = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, style = TextStyle(color = ColorProvider(Color.White), fontSize = 14.sp, textAlign = TextAlign.Center))
    }
}

/**
 * `StackWidget`: a `StackView` (`*_stackview_widget.xml`) with one card per
 * habit, swiped through, and the white bold label when there are none.
 */
@Composable
private fun StackedWidget(widgetId: Int, stack: StackWidgetViewModel) {
    val context = LocalContext.current
    val (w, h) = sizePx()
    val views = remember(stack, w, h) { stackRemoteViews(context, widgetId, stack, w, h) }
    AndroidRemoteViews(views, GlanceModifier.fillMaxSize())
}

internal fun stackRemoteViews(
    context: Context,
    widgetId: Int,
    stack: StackWidgetViewModel,
    w: Int,
    h: Int,
): RemoteViews {
    val views = RemoteViews(context.packageName, R.layout.widgets_stack)
    views.setTextViewText(R.id.widgets_stack_empty, stack.emptyLabel)
    views.setEmptyView(R.id.widgets_stack, R.id.widgets_stack_empty)
    val items = RemoteViewsCompat.RemoteCollectionItems.Builder().setHasStableIds(true).setViewTypeCount(1)
    stackItems(context, widgetId, stack, w, h).forEachIndexed { index, item -> items.addItem(index.toLong(), item) }
    RemoteViewsCompat.setRemoteAdapter(context, views, widgetId, R.id.widgets_stack, items.build())
    // One template per stack (StackWidgetType.getPendingIntentTemplate): toggles
    // go to the receiver; opening the habit or the value popup to the app.
    val toggles = stack.items.any { it.tap == WidgetTap.TOGGLETODAY }
    val template =
        if (toggles) {
            android.app.PendingIntent.getBroadcast(
                context,
                widgetId,
                android.content.Intent(context, WidgetActionReceiver::class.java),
                android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_MUTABLE,
            )
        } else {
            android.app.PendingIntent.getActivity(
                context,
                widgetId,
                android.content.Intent(context, WidgetActionActivity::class.java)
                    .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK),
                android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_MUTABLE,
            )
        }
    views.setPendingIntentTemplate(R.id.widgets_stack, template)
    return views
}

/** The stack's cards: each habit's widget bitmap, its tap as a fill-in intent. */
internal fun stackItems(
    context: Context,
    widgetId: Int,
    stack: StackWidgetViewModel,
    w: Int,
    h: Int,
): List<RemoteViews> {
    val scale = stackBitmapScale(context, stack.items.size, w, h)
    return stack.items.mapIndexed { index, item ->
        val bitmap = scaled(WidgetRenderer.render(context, item, w, h), scale)
        RemoteViews(context.packageName, R.layout.widgets_stack_item).apply {
            setImageViewBitmap(R.id.widgets_stack_image, bitmap)
            setContentDescription(R.id.widgets_stack_image, item.title)
            setOnClickFillInIntent(R.id.widgets_stack_item, WidgetIntents.fillIn(widgetId, "item$index", tapEvent(item)))
        }
    }
}

private fun tapEvent(vm: HabitWidgetViewModel): WidgetEvent =
    when (vm.tap) {
        WidgetTap.TOGGLETODAY -> WidgetEvent.ToggleRepetition(vm.uuid, vm.day)
        WidgetTap.EDITTODAY -> WidgetEvent.EditToday(vm.uuid, vm.day)
        WidgetTap.OPENHABIT -> WidgetEvent.OpenHabit(vm.uuid)
    }

/**
 * A stack sends all its bitmaps in one update, which the launcher caps at
 * 1.5 × a screenful of ARGB pixels (for both orientations). Scale the
 * cards down evenly when they would not fit.
 */
private fun stackBitmapScale(context: Context, count: Int, w: Int, h: Int): Float {
    if (count == 0) return 1f
    val m = context.resources.displayMetrics
    val budget = m.widthPixels.toLong() * m.heightPixels * 4 * 3 / 2 / 2 // two orientations
    val need = count.toLong() * w * h * 4
    return if (need <= budget) 1f else sqrt(budget.toDouble() / need).toFloat() * 0.95f
}

private fun scaled(bitmap: Bitmap, scale: Float): Bitmap =
    if (scale >= 1f) {
        bitmap
    } else {
        Bitmap.createScaledBitmap(
            bitmap,
            max(1, (bitmap.width * scale).toInt()),
            max(1, (bitmap.height * scale).toInt()),
            true,
        )
    }
